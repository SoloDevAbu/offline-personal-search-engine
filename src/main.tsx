import { createRoot } from "react-dom/client";
import App from "./app/App";
import "./styles/app.css";
if (import.meta.env.MODE === "probe") performance.mark("appModule");
createRoot(document.getElementById("root")!).render(<App />);
