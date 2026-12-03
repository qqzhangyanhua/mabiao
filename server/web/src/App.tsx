import { AuthProvider, useAuth } from "./auth";
import { Layout } from "./components/Layout";
import { ExportProvider } from "./export-action";
import { useHashRoute } from "./hooks";
import { allowedRoute, parseRoute } from "./lib/route";
import { LoginPage } from "./pages/LoginPage";
import { MemberPage } from "./pages/MemberPage";
import { MembersPage } from "./pages/MembersPage";
import { AlertsPage } from "./pages/AlertsPage";
import { OverviewPage } from "./pages/OverviewPage";
import { PricingPage } from "./pages/PricingPage";
import { ProjectPage } from "./pages/ProjectPage";
import { ProjectsPage } from "./pages/ProjectsPage";
import { SourcesPage } from "./pages/SourcesPage";
import { SessionPage } from "./pages/SessionPage";
import { SessionsPage } from "./pages/SessionsPage";
import { WorkTimelinePage } from "./pages/WorkTimelinePage";
import { I18nProvider } from "./i18n/provider";
import { ThemeProvider } from "./theme";
import { ViewProvider } from "./view";

function Routed() {
  const { profile } = useAuth();
  const hash = useHashRoute();
  const route = allowedRoute(parseRoute(hash), profile.role, profile.id);
  return (
    <ViewProvider route={route} hash={hash}>
      <ExportProvider>
        <Layout route={route}>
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
        </Layout>
      </ExportProvider>
    </ViewProvider>
  );
}

export function App() {
  return (
    <I18nProvider>
      <ThemeProvider>
        <AuthProvider signedIn={<Routed />} signedOut={<LoginPage />} />
      </ThemeProvider>
    </I18nProvider>
  );
}
