// Puts the looks of this device on the page (chapter 17): each as `data-NAME` of its root and as `--own-NAME`, for what is a number,
// a colour (`#…`) or a name (in quotes, as a font has them); what is null is as the styles have it. It runs before the page is read,
// so the first picture is right, and again whenever they change (`ui/src/shell/wears.ts`). Who adds one to `Dress`
// (crates/doors/src/device.rs) has it here at once.
window.wears = (dress) => {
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
};
