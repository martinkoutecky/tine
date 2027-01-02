const own = (name: string): string => name.normalize("NFC"); //~ name

export const isSame = (a: string, b: string): boolean => own(a).toLowerCase() === b["toLowerCase"](); //~ name
export const shown = (name: string): string => name.trim();

type PageName = { readonly "the name of a page": never };
export const isOne = (a: PageName | null, b: PageName): boolean => a === b; //~ name
export const isThere = (all: readonly PageName[], a: PageName): boolean => all.includes(a); //~ name
export const isNone = (a: PageName | null): boolean => a === null;
