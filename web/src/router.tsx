import { createRoute, createRouter } from "@tanstack/react-router";
import { rootRoute } from "./layout";
import { OverviewPage } from "./pages/Overview";
import { ServicesPage } from "./pages/Services";
import { ErrorsPage } from "./pages/Errors";
import { LogsPage } from "./pages/Logs";

const indexRoute = createRoute({ getParentRoute: () => rootRoute, path: "/", component: OverviewPage });
const servicesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/services",
  component: ServicesPage,
});
const errorsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/errors",
  component: ErrorsPage,
});
const logsRoute = createRoute({ getParentRoute: () => rootRoute, path: "/logs", component: LogsPage });

const routeTree = rootRoute.addChildren([
  indexRoute,
  servicesRoute,
  errorsRoute,
  logsRoute,
]);

export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
