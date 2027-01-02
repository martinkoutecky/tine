// Puts the looks of this device on the page (chapter 17): each as `data-NAME` of its root and as `--own-NAME`, for what is a number,
// a colour (`#…`) or a name (in quotes, as a font has them); what is null is as the styles have it. It runs before the page is read,
// so the first picture is right, and again whenever they change (`ui/src/shell/wears.ts`). Who adds one to `Dress`
// (crates/doors/src/device.rs) has it here at once.
const systemIsDark = matchMedia("(prefers-color-scheme: dark)");
const saysHowDark = () => {
  const root = document.documentElement;
  root.dataset.theme = root.dataset.look === "Dark" || (root.dataset.look !== "Light" && systemIsDark.matches) ? "dark" : "light"; // for a style sheet of his own
  root.classList.toggle("tine-author-marks-off", root.dataset.authors === "Hidden");
};
systemIsDark.addEventListener("change", saysHowDark);
/** What a theme made by others has where he has chosen nothing himself, and the element that wears its colours: the page, or its small picture in the settings. */
const madeOn = (element, made) => {
  for (const name of [...element.style]) if (name.startsWith("--given-")) element.style.removeProperty(name);
  for (const mode of ["light", "dark"]) for (const [name, colour] of Object.entries(made?.[mode] ?? {})) element.style.setProperty(`--given-${mode}-${name.slice(5)}`, colour);
};
const listOf = (fonts) => fonts.split(",").map((one) => one.trim().replace(/^["']|["']$/g, "")).filter(Boolean).map((one) => (/^(serif|sans-serif|monospace|cursive|system-ui)$/.test(one) ? one : JSON.stringify(one))).join(", ");
window.wearsMade = madeOn;
window.wears = ({ made, ...chosen }) => {
  const dress = { ...chosen, colours: made ? "Made" : chosen.colours };
  const root = document.documentElement;
  for (const [name, value] of Object.entries(dress)) {
    if (value === null) {
      delete root.dataset[name];
      root.style.removeProperty(`--own-${name}`);
    } else {
      root.dataset[name] = value;
      root.style.setProperty(`--own-${name}`, typeof value === "string" && !value.startsWith("#") ? JSON.stringify(value) : value);
    }
  }
  madeOn(root, made);
  for (const [name, value] of [["text_font", made?.text_font], ["title_font", made?.title_font], ["code_font", made?.code_font]]) {
    if (dress[name] === null && value) {
      root.dataset[name] = value;
      root.style.setProperty(`--own-${name}`, listOf(value));
    }
  }
  const says = { made_letters: made?.has_serifs && dress.style === null, made_days: made?.has_large_days && dress.style === null, made_line: made?.line && dress.style === null };
  for (const [name, is] of Object.entries(says)) is ? (root.dataset[name] = "true") : delete root.dataset[name];
  if (says.made_line) root.style.setProperty("--given-line", made.line);
  saysHowDark();
};
