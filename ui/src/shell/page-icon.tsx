// A page's icon (chapter 04): an emoji, a few letters, or a picture of the graph.
import { createSignal, For } from "solid-js";
import type { Icon, PageName } from "../channel";
import { say } from "../speech";
import { said } from "../surface";
import type { Frame } from "./frame";
import { once } from "./leading";
import { asked, Buttons, submission, TextField } from "./parts";
import "./page-icon.css";

/** Some to begin with; any other is typed. */
const SOME = [..."📌⭐❤🔥✅❓❗💡📖📚📝📅🗂📦🔧🔨💻🔬🧮📈💰🏠🏢🚲🚗✈🗺🌍🌱🌳🌞🌧🍎🍳☕🎓🎵🎨🎬📷⚽🏃🧘💊🐈🐕👤👪💬📞✉🔑🔒"].map((one) => (/\p{Emoji_Presentation}/u.test(one) ? one : `${one}\uFE0F`)); // else it is drawn as a letter

const written = (icon: Icon | null | undefined): string => (!icon ? "" : "Words" in icon ? icon.Words : `../${icon.Picture}`);

export async function chooseIcon(frame: Frame, name: PageName): Promise<boolean> {
  const { signal, window } = frame;
  const [standing, answer] = await Promise.all([window.standing(name, signal), once(frame.core, { Named: { names: [name] } }, 1, signal)]);
  if (!standing) return false;
  if (!answer) throw new Error();
  const before = written("Names" in answer.rows ? answer.rows.Names[0]?.icon : null);
  return asked(say("page.iconAsk", { page: said(standing.name) }), (close, accepted) => {
    const [icon, setIcon] = createSignal(before);
    const submit = submission(close);
    const gives = (icon: string): Promise<boolean> => window.accept({ SetIcon: { page: standing.page, icon: icon.trim() || null } });
    return (
      <>
        <TextField type="text" class="wide" autocomplete="off" spellcheck={false} label={say("page.icon")} value={before} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setIcon(e.currentTarget.value)} />
        <div class="icons" role="group" aria-label={say("page.iconSome")}>
          <For each={SOME}>
            {(one) => (
              <button type="button" onClick={() => submit(() => gives(one), accepted)}>
                {one}
              </button>
            )}
          </For>
        </div>
        <p class="note">{say("page.iconText")}</p>
        <Buttons yes={say(before && !icon().trim() ? "page.iconNone" : "page.iconYes")} does={() => gives(icon())} accepted={accepted} close={close} not={icon().trim() === before} />
      </>
    );
  });
}
