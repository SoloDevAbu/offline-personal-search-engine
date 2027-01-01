// Bind the stable React factory once. Passing children as arguments avoids
// serializing a children property for each element in the production bundle.
import React from "react";
export const { Fragment, createElement } = React;
