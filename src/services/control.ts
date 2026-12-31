// Separate probe entry. Same window, diagnostics and readiness handshake,
// without React, application styles, result subscriptions or test fixtures.
import { capture, check } from "./diagnostics";
if (import.meta.env.MODE === "probe") {
  check(true).then(({ data, ipc }) => {
    if (data.fts5 && data.sqlite === 8) capture(ipc);
  });
}
