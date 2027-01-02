// The words that `glass` shows or says beside a text. It knows no language; a new one stands in `Says` there, and here.
import { say } from "../../speech";
import { boxName } from "../box-name";
import type { Says } from "../glass";
import { whyNotShown } from "../read-only";

export const SAYS: Says = {
  boxName,
  tickName: (isDone) => (isDone ? say("task.open") : say("task.finish")),
  dateName: (which) => (which === "Deadline" ? say("date.Deadline") : say("date.Scheduled")),
  notShown: whyNotShown,
  forCopy: () => [say("notice.copy"), say("calculated.copied")],
};
