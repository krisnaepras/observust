import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "@tanstack/react-router";
import { AppProvider } from "./state";
import { router } from "./router";
import "./styles.css";

const root = document.getElementById("root");
if (!root) throw new Error("Elemen #root tidak ditemukan");

createRoot(root).render(
  <StrictMode>
    <AppProvider>
      <a className="skip-link" href="#main">
        Lewati ke konten
      </a>
      <RouterProvider router={router} />
    </AppProvider>
  </StrictMode>,
);
