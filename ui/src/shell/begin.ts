// The first of the window. If anything goes wrong before it is made, it stays white and knows no key: so the app is told, and asks
// what to do. (WebKit fires no event for a module that fails behind an `await` of its own.)
import { notBegun } from "../channel";

import("./main").catch((why: Error) => notBegun(String(why)));
