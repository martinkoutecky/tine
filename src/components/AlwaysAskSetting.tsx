import { settings, Field, Toggle } from "../prefs/settingsForm";
import type { JSX } from "solid-js";
import { conflictPolicyAlwaysAsk, setConflictPolicyAlwaysAsk } from "../conflictPolicy";
/** Settings → Backups & recovery: hold even clean external changes for review
 *  (src/conflictPolicy.ts; Guide "Files, external edits, and backups"). */
export function AlwaysAskSetting(): JSX.Element {
  return (
    <Field
      setting={settings["settings-prose-always-ask-before-applying-an-external-change"]}

    >
      <Toggle on={conflictPolicyAlwaysAsk()} onClick={() => setConflictPolicyAlwaysAsk(!conflictPolicyAlwaysAsk())} />
    </Field>
  );
}
