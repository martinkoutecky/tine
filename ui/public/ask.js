// The page of a question of the app's own: app/src/ask.rs
const { invoke } = __TAURI_INTERNALS__;
const add = (parent, kind, text) => Object.assign(parent.appendChild(document.createElement(kind)), { textContent: text });

const [asks, about, answers] = await invoke("asked");
add(document.body, "h1", asks);
const words = add(document.body, "p", about);
const row = add(document.body, "footer", "");
const answer = (number) => invoke("answers", { number });
const copy = ([text, then]) => {
  const all = add(document.body, "textarea", text);
  all.select();
  if (document.execCommand("copy")) words.textContent = `${about}\n\n${then}`;
  all.remove();
};
const buttons = answers.map(([says, copied], number) => {
  const button = add(row, "button", says);
  button.onclick = () => (copied ? (copy(copied), button.focus()) : answer(number));
  return button;
});
buttons.at(-1).focus();
addEventListener("keydown", (e) => {
  const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (step) buttons[buttons.indexOf(document.activeElement) + step]?.focus();
  if (e.key === "Escape") answer(answers.length - 1);
});
invoke("shows");
