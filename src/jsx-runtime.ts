// Bind React's CommonJS exports once so Rollup can use local identifiers at
// every JSX call site. No wrapper components or changes to element semantics.
import runtime from "react/jsx-runtime";
export const { Fragment, jsx, jsxs } = runtime;
