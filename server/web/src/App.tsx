import { lazy, Suspense } from "react";
import { AuthProvider, useAuth } from "./auth";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Layout } from "./components/Layout";
import { ExportProvider } from "./export-action";
import { useHashRoute } from "./hooks";
import { allowedRoute, parseRoute } from "./lib/route";
import { LoginPage } from "./pages/LoginPage";
import { I18nProvider } from "./i18n/provider";
import { ThemeProvider } from "./theme";
import { ViewProvider } from "./view";

const OverviewPage = lazy(() => import("./pages/OverviewPage").then((m) => ({ default: m.OverviewPage })));
const MembersPage = lazy(() => import("./pages/MembersPage").then((m) => ({ default: m.MembersPage })));
const MemberPage = lazy(() => import("./pages/MemberPage").then((m) => ({ default: m.MemberPage })));
const ProjectsPage = lazy(() => import("./pages/ProjectsPage").then((m) => ({ default: m.ProjectsPage })));
const ProjectPage = lazy(() => import("./pages/ProjectPage").then((m) => ({ default: m.ProjectPage })));
const SourcesPage = lazy(() => import("./pages/SourcesPage").then((m) => ({ default: m.SourcesPage })));
const SessionPage = lazy(() => import("./pages/SessionPage").then((m) => ({ default: m.SessionPage })));
const SessionsPage = lazy(() => import("./pages/SessionsPage").then((m) => ({ default: m.SessionsPage })));
const WorkTimelinePage = lazy(() =>
  import("./pages/WorkTimelinePage").then((m) => ({ default: m.WorkTimelinePage })),
);
const AlertsPage = lazy(() => import("./pages/AlertsPage").then((m) => ({ default: m.AlertsPage })));
const PricingPage = lazy(() => import("./pages/PricingPage").then((m) => ({ default: m.PricingPage })));

function PageFallback() {
  return <div className="p-6 text-sm text-muted-foreground" aria-busy="true" />;
}

function Routed() {
  const { profile } = useAuth();
  const hash = useHashRoute();
  const route = allowedRoute(parseRoute(hash), profile.role, profile.id);
  return (
    <ViewProvider route={route} hash={hash}>
      <ExportProvider>
        <Layout route={route}>
          <ErrorBoundary resetKey={hash}>
            <Suspense fallback={<PageFallback />}>
              {route.page === "overview" && <OverviewPage />}
              {route.page === "members" && <MembersPage />}
              {route.page === "member" && <MemberPage key={route.accountId} accountId={route.accountId} />}
              {route.page === "projects" && <ProjectsPage />}
              {route.page === "sources" && <SourcesPage />}
              {route.page === "project" && <ProjectPage key={route.projectId} projectId={route.projectId} />}
              {route.page === "session" && <SessionPage key={route.sessionId} sessionId={route.sessionId} />}
              {route.page === "timeline" && <WorkTimelinePage />}
              {route.page === "sessions" && <SessionsPage />}
              {route.page === "alerts" && <AlertsPage />}
              {route.page === "pricing" && <PricingPage />}
            </Suspense>
          </ErrorBoundary>
        </Layout>
      </ExportProvider>
    </ViewProvider>
  );
}

export function App() {
  return (
    <I18nProvider>
      <ThemeProvider>
        <ErrorBoundary>
          <AuthProvider signedIn={<Routed />} signedOut={<LoginPage />} />
        </ErrorBoundary>
      </ThemeProvider>
    </I18nProvider>
  );
}
