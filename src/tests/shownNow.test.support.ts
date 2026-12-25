import { pageClock } from "../document/queryResultsEpoch";

/** For fixtures written by hand: the numbers a block, a page or a result group gets when the app makes it now. */
export const blockNow = () => ({ givenAt: pageClock(), underAt: pageClock() });
export const pageNow = () => ({ loadedAt: pageClock() });
export const readNow = () => ({ readAt: pageClock() });
