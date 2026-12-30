import { type EncodeNeed, type PlannedChange } from "../../lib/encode";
import { N, t } from "../../lib/i18n";
import { isMp4Like } from "./container";
import type { PlanStep } from "./planSteps";
import { fixesAnything } from "./fixPlan";


const NEED_LABEL: Record<EncodeNeed, string> = { none: N("No encoding"), audio: N("Audio"), video: N("Video"), unknown: N("Unknown") };
const CHANGE_LABEL: Record<PlannedChange, string> = { none: N("Unchanged"), patch: N("Patch"), remux: N("Remux"), audio: N("Audio encoding"), reencode: N("Re-encode"), unknown: N("Unknown") };

export const needLabel = (need: EncodeNeed | undefined): string => t(NEED_LABEL[need ?? "unknown"]);
/** What the preview calls one finding it resolves: every encoding is just "Encoding" there. */
export const findingLabel = (change: PlannedChange): string =>
  change === "audio" || change === "reencode" || change === "unknown" ? t(N("Encoding")) : changeLabel(change);
export const changeLabel = (change: PlannedChange | undefined): string => t(CHANGE_LABEL[change ?? "unknown"]);

export type PrepareConfirm = {
  /** What Prepare is about to do to this file, in the words the confirmation shows. */
  lines: string[];
  /** The video has to be re-encoded, which only the level „Encode audio and video“ allows (ADR 0008). */
  reencode: boolean;
};

/**
 * What the confirmation for one file says: the server's Kodierbedarf, in words, and what a level does
 * with it. `deleteOriginal` is the setting „Delete original“, or null when it cannot be read.
 */
export function prepareConfirm(file: { suffix: string; encode_need?: EncodeNeed | undefined }, deleteOriginal: boolean | null = null): PrepareConfirm {
  const mp4 = isMp4Like(file.suffix);
  const container = mp4 ? [] : [containerLine(file.suffix, deleteOriginal)];
  if (file.encode_need === "video") {
    return {
      lines: [t("The video has to be re-encoded. That only runs with “Encode audio and video”; otherwise the file stays as it is and the job says so."), ...container],
      reencode: true,
    };
  }
  if (file.encode_need === "audio") {
    return { lines: [t("Audio has to be encoded. That only runs with “Encode audio” or higher; otherwise the file stays as it is and the job says so."), ...container], reencode: false };
  }
  if (file.encode_need === "unknown") {
    return { lines: [t("The encoding need is not known yet. The run keeps to the level you choose and says so if the file needs more."), ...container], reencode: false };
  }
  if (mp4) {
    return { lines: [t("Prepare rewrites this MP4 in place where needed. Files already at the target are left alone.")], reencode: false };
  }
  return { lines: [containerLine(file.suffix, deleteOriginal)], reencode: false };
}

/** What Prepare does with another container: the new MP4 beside it, and whether the old file goes. */
function containerLine(suffix: string, deleteOriginal: boolean | null): string {
  if (deleteOriginal === true) return t("Prepare writes an MP4 next to this {suffix} file. The original is removed once the new MP4 passes verification.", { suffix });
  if (deleteOriginal === false) return t("Prepare writes an MP4 next to this {suffix} file. The original is kept. An application such as Radarr keeps using it instead of the MP4.", { suffix });
  return t("Prepare writes an MP4 next to this {suffix} file. Whether the original is removed depends on the setting “Delete original”, which cannot be read right now.", { suffix });
}

/**
 * Whether queueing Prepare for this file can change anything. Another container is always worth
 * preparing unless its converted MP4 is already kept next to it; an MP4 needs a violation Prepare
 * resolves or a subtitle file to merge. A file that needs encoding, or whose need is not known yet,
 * is offered too: the preview sets the allowance and the run enforces it.
 */
export function preparable(file: {
  discovery_state: string;
  suffix: string;
  converted_kept?: boolean | undefined;
  /** From the server: Prepare would take the file by its state alone. */
  preparable: boolean;
  /** From the server: the one state of the file. */
  state: string;
  compliance_reasons?: string[] | undefined;
  fix_status?: string | null | undefined;
  encode_need?: EncodeNeed | undefined;
  planned_steps?: ReadonlyArray<PlanStep> | undefined;
}): boolean {
  if (file.discovery_state !== "present" || file.fix_status || file.converted_kept) return false;
  if (!isMp4Like(file.suffix)) return true;
  if (file.encode_need === "audio" || file.encode_need === "video" || file.encode_need === "unknown") return true;
  return file.preparable && fixesAnything(file);
}
