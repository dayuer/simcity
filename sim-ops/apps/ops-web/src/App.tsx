import { useEffect } from "react";
import {
  BrowserRouter,
  Navigate,
  Route,
  Routes,
  useNavigate,
} from "react-router-dom";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { ConfigProvider, Spin } from "antd";
import zhCN from "antd/locale/zh_CN";
import { fetchMe, setUnauthorizedHandler } from "./api/hub";
import { HubLayout } from "./components/HubLayout";
import { GameProvider } from "./context/GameContext";
import { AuditPage } from "./pages/AuditPage";
import { ChaptersPage } from "./pages/chapters";
import { HomePage } from "./pages/home";
import { LoginPage } from "./pages/LoginPage";
import { GameplayConfigPage } from "./pages/gameplay-config";
import { BatchGrantPage } from "./pages/grants/BatchGrantPage";
import { ModerationPage } from "./pages/moderation";
import { OnlinePage } from "./pages/online";
import { OpsConfigPage } from "./pages/ops-config/OpsConfigPage";
import { PlayerDetailPage } from "./pages/players/PlayerDetailPage";
import { PlayerSearchPage } from "./pages/players/PlayerSearchPage";
import {
  BatchComparePage,
  InvestigationsPage,
  NightTimelinePage,
} from "./pages/replay";

export function createAppQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        refetchOnWindowFocus: false,
      },
    },
  });
}

function RequireAuth() {
  const { data: me, isLoading, isError } = useQuery({
    queryKey: ["me"],
    queryFn: fetchMe,
  });

  if (isLoading) {
    return (
      <div style={{ minHeight: "100vh", display: "grid", placeItems: "center" }}>
        <Spin size="large" />
      </div>
    );
  }

  if (isError || !me) {
    return <Navigate to="/login" replace />;
  }

  return (
    <GameProvider>
      <HubLayout username={me.username} />
    </GameProvider>
  );
}

export function AppRoutes() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  useEffect(() => {
    setUnauthorizedHandler(() => {
      queryClient.setQueryData(["me"], null);
      navigate("/login", { replace: true });
    });
    return () => setUnauthorizedHandler(null);
  }, [navigate, queryClient]);

  return (
    <Routes>
      <Route path="/login" element={<LoginPage />} />
      <Route element={<RequireAuth />}>
        <Route path="/" element={<HomePage />} />
        <Route path="/online" element={<OnlinePage />} />
        <Route path="/audit" element={<AuditPage />} />
        <Route path="/players" element={<PlayerSearchPage />} />
        <Route path="/players/:playerId" element={<PlayerDetailPage />} />
        <Route path="/grants" element={<BatchGrantPage />} />
        <Route path="/ops-config" element={<OpsConfigPage />} />
        <Route path="/nights" element={<InvestigationsPage />} />
        <Route path="/nights/replays/:jobId" element={<NightTimelinePage />} />
        <Route path="/nights/compare" element={<BatchComparePage />} />
        <Route path="/moderation" element={<ModerationPage />} />
        <Route path="/gameplay-config" element={<GameplayConfigPage />} />
        <Route path="/chapters" element={<ChaptersPage />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}

const defaultQueryClient = createAppQueryClient();

export function App() {
  return (
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={defaultQueryClient}>
        <BrowserRouter>
          <AppRoutes />
        </BrowserRouter>
      </QueryClientProvider>
    </ConfigProvider>
  );
}
