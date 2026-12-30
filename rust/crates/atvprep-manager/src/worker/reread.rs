//! Neu einlesen: after a preparation that changed a file name, ask the application that manages
//! the film or series to look at its folder again (ADR 0012).
//!
//! Each configured application lists what it manages; the folder directly under the library names
//! the entry, so no path mapping between host and containers is needed. Exactly one entry over all
//! applications gets the command, anything else only a warning. Nothing here fails an item.

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use reqwest::{
    Url,
    blocking::{Client, RequestBuilder, Response},
    header::HeaderValue,
    redirect::Policy,
};
use serde_json::{Value, json};

/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(15);
/// How often a request is tried, and the pause between two tries.
const ATTEMPTS: u32 = 3;
const PAUSE: Duration = Duration::from_secs(2);

/// An application that can be told to reread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Radarr,
    Sonarr,
    /// Version 3, a Radarr fork with the same calls (checked against v3.6.5-release.1886).
    Whisparr,
}

impl App {
    /// The name in log lines.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Whisparr => "Whisparr",
        }
    }

    /// The section of the configuration file.
    #[must_use]
    pub const fn section(self) -> &'static str {
        match self {
            Self::Radarr => "radarr",
            Self::Sonarr => "sonarr",
            Self::Whisparr => "whisparr",
        }
    }

    /// Lists every entry with its `id` and the `path` of its folder.
    const fn list_path(self) -> &'static str {
        match self {
            Self::Radarr | Self::Whisparr => "api/v3/movie",
            Self::Sonarr => "api/v3/series",
        }
    }

    /// The command that rescans the files of one entry.
    fn command(self, id: i64) -> Value {
        match self {
            Self::Radarr | Self::Whisparr => json!({"name": "RescanMovie", "movieId": id}),
            Self::Sonarr => json!({"name": "RescanSeries", "seriesId": id}),
        }
    }
}

/// A configured application: where it is, and the key it asks for.
#[derive(Clone)]
pub struct Application {
    app: App,
    base: Url,
    /// Marked sensitive, so that no `Debug` output shows it.
    key: HeaderValue,
}

impl Application {
    /// The application of one configuration section; `None` when nothing is configured.
    ///
    /// # Errors
    ///
    /// Only one of URL and key file is set, the URL is no plain HTTP(S) address, or the key file
    /// cannot be read or holds no key. The message never contains the key or the URL.
    pub fn load(
        app: App,
        url: Option<&str>,
        key_file: Option<&Path>,
    ) -> Result<Option<Self>, String> {
        let section = app.section();
        let (url, key_file) = match (url, key_file) {
            (None, None) => return Ok(None),
            (Some(url), Some(key_file)) => (url, key_file),
            (Some(_), None) => return Err(format!("[{section}] has a url but no api_key_file")),
            (None, Some(_)) => return Err(format!("[{section}] has an api_key_file but no url")),
        };
        let mut base = Url::parse(url)
            .ok()
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .ok_or_else(|| {
                format!("[{section}] url must be an http or https address without credentials")
            })?;
        // A URL base such as `/radarr` keeps its last segment when the API path is joined.
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        let key = std::fs::read_to_string(key_file).map_err(|error| {
            format!(
                "[{section}] api_key_file {} cannot be read: {error}",
                key_file.display()
            )
        })?;
        let mut key = Some(key.trim())
            .filter(|key| !key.is_empty())
            .and_then(|key| HeaderValue::from_str(key).ok())
            .ok_or_else(|| {
                format!(
                    "[{section}] api_key_file {} holds no API key",
                    key_file.display()
                )
            })?;
        key.set_sensitive(true);
        Ok(Some(Self { app, base, key }))
    }

    /// The ids of the entries whose folder is called `folder`.
    fn find(&self, client: &Client, folder: &str, stop: &AtomicBool) -> Result<Vec<i64>, String> {
        let url = self.url(self.app.list_path())?;
        let entries: Vec<Value> = self.send(stop, || client.get(url.clone()), Response::json)?;
        Ok(entries
            .iter()
            .filter(|entry| {
                entry["path"].as_str().is_some_and(|path| {
                    path.trim_end_matches(['/', '\\'])
                        .rsplit(['/', '\\'])
                        .next()
                        == Some(folder)
                })
            })
            .filter_map(|entry| entry["id"].as_i64())
            .collect())
    }

    fn rescan(&self, client: &Client, id: i64, stop: &AtomicBool) -> Result<(), String> {
        let url = self.url("api/v3/command")?;
        let command = self.app.command(id);
        self.send(stop, || client.post(url.clone()).json(&command), |_| Ok(()))
    }

    fn url(&self, path: &str) -> Result<Url, String> {
        self.base
            .join(path)
            .map_err(|_| format!("{} has an unusable url", self.app.name()))
    }

    /// Send a request, a few times if need be. The error says what went wrong without repeating
    /// anything of the request or the answer.
    fn send<T>(
        &self,
        stop: &AtomicBool,
        request: impl Fn() -> RequestBuilder,
        read: impl Fn(Response) -> reqwest::Result<T>,
    ) -> Result<T, String> {
        let name = self.app.name();
        let mut failure = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                pause(stop);
            }
            if stop.load(Ordering::Acquire) {
                return Err("the manager is shutting down".to_owned());
            }
            let answer = request().header("X-Api-Key", self.key.clone()).send();
            failure = match answer {
                Ok(response) if response.status().is_success() => match read(response) {
                    Ok(value) => return Ok(value),
                    Err(_) => format!("{name} sent an unreadable answer"),
                },
                Ok(response) => format!(
                    "{name} refused the request (HTTP {})",
                    response.status().as_u16()
                ),
                Err(error) if error.is_timeout() => format!("{name} did not answer in time"),
                Err(_) => format!("{name} could not be reached"),
            };
        }
        Err(failure)
    }
}

/// Wait between two tries, unless the manager stops.
fn pause(stop: &AtomicBool) {
    let started = Instant::now();
    while started.elapsed() < PAUSE && !stop.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What the item log says about rereading after a successful preparation of `relative`, a path
/// inside its library. `source_removed` tells that the file now has another name. While the
/// applications answer, `alive` is called about once a second.
pub(super) fn after_prepare(
    applications: &[Application],
    relative: &str,
    source_removed: bool,
    stop: &AtomicBool,
    mut alive: impl FnMut(),
) -> String {
    let path = Path::new(relative);
    if !source_removed {
        let in_place = path
            .extension()
            .and_then(|suffix| suffix.to_str())
            .is_some_and(|suffix| {
                ["mp4", "m4v", "mov"]
                    .iter()
                    .any(|mp4| suffix.eq_ignore_ascii_case(mp4))
            });
        return if in_place {
            "Not reread: the file name did not change".to_owned()
        } else {
            "Not reread: the original stays, the application keeps using it".to_owned()
        };
    }
    // The folder directly under the library; a series keeps its season folders below it.
    let mut parts = path.components();
    let (Some(folder), Some(_)) = (parts.next(), parts.next()) else {
        return "Warning: not reread: the file has no folder of its own in the library".to_owned();
    };
    let folder = folder.as_os_str().to_string_lossy();
    let result = std::thread::scope(|scope| {
        let worker = scope.spawn(|| attempt(applications, &folder, stop));
        let mut beat = Instant::now();
        while !worker.is_finished() {
            std::thread::sleep(Duration::from_millis(100));
            if beat.elapsed() >= Duration::from_secs(1) {
                alive();
                beat = Instant::now();
            }
        }
        worker
            .join()
            .unwrap_or_else(|_| Err("the request broke off".to_owned()))
    });
    match result {
        Ok(app) => format!(
            "Reread: {} was asked to reread the folder \"{folder}\"",
            app.name()
        ),
        Err(why) => format!("Warning: not reread: {why}"),
    }
}

fn attempt(applications: &[Application], folder: &str, stop: &AtomicBool) -> Result<App, String> {
    // The key goes to the configured address only: no proxy of the environment, no redirect.
    let client = Client::builder()
        .timeout(TIMEOUT)
        .no_proxy()
        .redirect(Policy::none())
        .build()
        .map_err(|_| "cannot create an HTTP client".to_owned())?;
    // Every application is asked: a single match counts only if nobody else could have it.
    let mut matches = Vec::new();
    for application in applications {
        for id in application.find(&client, folder, stop)? {
            matches.push((application, id));
        }
    }
    let names = || {
        applications
            .iter()
            .map(|application| application.app.name())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match matches.as_slice() {
        [(application, id)] => {
            application.rescan(&client, *id, stop)?;
            Ok(application.app)
        }
        [] => Err(format!(
            "no entry for the folder \"{folder}\" in {}",
            names()
        )),
        several => Err(format!(
            "{} entries for the folder \"{folder}\" in {}",
            several.len(),
            names()
        )),
    }
}
