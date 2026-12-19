export const comparePageListNames = (() => {
  const compareInLocale = new Intl.Collator(undefined, { numeric: true, sensitivity: "accent" }).compare;
  // POSIX collation distinguishes case even with accent sensitivity.
  return compareInLocale("a", "A") === 0
    ? compareInLocale
    : (a, b) => compareInLocale(a.toLowerCase(), b.toLowerCase());
})();
