#!/bin/sh
# Render the Gitea installer from the tagged install.sh on stdin.
set -eu

awk -v tag="${1:?usage: render-gitea-installer.sh TAG < install.sh}" '
    BEGIN {
        if (tag !~ /^v[0-9][0-9A-Za-z.+-]*$/) exit 1
        host = "https://git.ch-luethy.ch"
        url = host "/chl/atvprep-rs/releases/download/" tag "/install.sh"
    }
    /^# BEGIN INSTALLER CONFIG$/ {
        if (++starts != 1 || ends) exit 1
        replacing = 1
        print "#   curl -fsSL " url " | sudo sh"
        print "#   ... | sudo sh -s -- servarr sonarr /pfad/zu/sonarr-config/atvprep-hook"
        print "DEFAULT_HOST=" host
        printf "NEW_HOOK_APPS=%csonarr radarr%c\n", 39, 39
        printf "installer_url() { echo %c%s%c; }\n", 39, url, 39
        next
    }
    /^# END INSTALLER CONFIG$/ {
        if (!replacing) exit 1
        ends++
        replacing = 0
        next
    }
    !replacing { print }
    END { if (starts != 1 || ends != 1) exit 1 }
'
