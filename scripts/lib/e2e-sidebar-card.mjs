/** The selector of the right sidebar's card with this title, once it is there.
 * A card's address is a number, so it stays when its page gets another name. */
export async function cardSelector(browser, title) {
  let address;
  await browser.waitUntil(async () => {
    address = await browser.execute((wanted) => [...document.querySelectorAll("[data-sidebar-surface]")]
      .find((card) => card.querySelector(".rs-item-title")?.textContent?.trim() === wanted)?.dataset.sidebarSurface, title);
    return !!address;
  }, { timeout: 10_000, timeoutMsg: `no sidebar card ${title}` });
  return `[data-sidebar-surface="${address}"]`;
}
