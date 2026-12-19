import { createContext } from "solid-js";
import type { SheetCellCtx } from "../actions";

export const SheetCellContext = createContext<SheetCellCtx | null>(null);
