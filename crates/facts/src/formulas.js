(() => {
  const from = document.currentScript.dataset.from;
  const style = document.createElement("link");
  const script = document.createElement("script");
  style.rel = "stylesheet";
  style.href = from + "formulas.css";
  script.src = from + "formulas.js";
  script.onload = () => {
    for (const one of document.querySelectorAll(".slot.math .formula[data-tex]")) {
      const written = one.textContent;
      try {
        katex.render(one.dataset.tex, one, { displayMode: one.dataset.display === "1", throwOnError: true, strict: false, trust: false, maxSize: 100, maxExpand: 1000 });
      } catch {
        one.textContent = written;
      }
    }
  };
  document.head.append(style, script);
})();
