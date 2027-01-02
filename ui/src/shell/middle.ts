/**
 * WebKitGTK pastes with the middle button whatever the page says to the press, and where the focus is, not where the mouse is.
 * So a tab closed or a link followed by it would put something over what is selected in the text. It pastes only where the
 * press was meant for text.
 */
export function middleButtonPastesOnlyInText(): void {
  let taken = false;
  window.addEventListener("mousedown", (e) => {
    const inText = e.target instanceof Element && e.target.closest(".cm-content, input, textarea");
    taken = e.button === 1 && (e.defaultPrevented || !inText);
  });
  window.addEventListener("keydown", () => void (taken = false), true);
  window.addEventListener(
    "paste",
    (e) => {
      if (!taken) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    },
    true,
  );
}
