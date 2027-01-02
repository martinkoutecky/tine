// What every view of the window is put together from (design/17). There is one of each; none knows what it shows.
export { Action } from "./action";
export { openChoices } from "./choices";
export { Choose } from "./choose";
export { ask, asked, Buttons, checkedAction, openDialog, type Question } from "./dialog";
export { Icon, IconButton, type Picture } from "./icon";
export { cameUp, clear, closeMenus, type Layer, layers, open, opens, pressedInto, Room } from "./layers";
export { Above, type FieldOf, givesBack, goesOn, handsOver, TextField, losesPlace, type Owner } from "./field";
export { goesBack, keepsKeys } from "./back";
export { lifetime, submission } from "./press";
export { lineOf, List, type Part } from "./list";
export { type Choice, choiceOf, type Entry } from "./entry";
export { openPicker, type Picking } from "./picker";
export { begins, keepsSteps, undoes } from "./undoing";
export { WrittenLine } from "./written";
export { escape, isUnder, opensHere, over } from "./over";
export { type Box, boxOf, excludeFromRoom, placeAt, pointOf, room, type Spot } from "./place";
