import type { JSX } from "solid-js";
import "./two.css";

/** A name as one.tsx has it. */
export const Row = (props: { readonly class: string }): JSX.Element => <p class="row" classList={{ [props.class]: true }}><b class="head" /></p>;
