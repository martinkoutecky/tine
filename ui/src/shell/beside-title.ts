// What stands beside the title of a page: who has something to offer there gives it here.
import { createReaction, createRoot } from "solid-js";
import { isPublished, type SectionPage } from "../channel";
import type { Offer } from "../surface";
import { offerToCarry } from "./carrying";
import { onNewDay } from "./days";
import type { Do } from "./do";
import { signsAtTitle } from "./favourites";
import { signsOf } from "./went";

const offersOf = (page: SectionPage, all: Do): readonly Offer[] =>
  [...(isPublished ? [] : signsAtTitle(page, all)), ...signsOf(page, all), offerToCarry(all.frame, page)].filter((one) => one !== null);

/** The same; and when a setting, a word, a list or whatever else was read for one of them is otherwise, all are drawn anew. */
export function offersBeside(all: () => Do): (page: SectionPage) => readonly Offer[] {
  const asked = new Map<SectionPage["page"], () => void>();
  const anew = (): void => {
    for (const end of asked.values()) end();
    asked.clear();
    all().frame.window.offersAnew();
  };
  onNewDay(anew);
  return (page) =>
    createRoot((end) => {
      asked.get(page.page)?.();
      asked.set(page.page, end);
      let offers: readonly Offer[] = [];
      createReaction(anew)(() => void (offers = offersOf(page, all())));
      return offers;
    }, null); // of nobody: it may be asked from what ends the one before
}
