import { createRoute, createRouter } from "@tanstack/react-router";
import { rootRoute } from "./layout";
import { OverviewPage } from "./pages/Overview";
import { ServicesPage } from "./pages/Services";
import { LogsPage } from "./pages/Logs";

const indexRoute = createRoute({ getParentRoute: () => rootRoute, path: "/", component: OverviewPage });
const servicesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/services",
  component: ServicesPage,
});
const logsRoute = createRoute({ getParentRoute: () => rootRoute, path: "/logs", component: LogsPage });

const routeTree = rootRoute.addChildren([indexRoute, servicesRoute, logsRoute]);

export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
