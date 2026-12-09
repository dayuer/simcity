import { createContext, useContext, useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { fetchGames, fetchManifest, type GameItem, type Manifest } from "../api/hub";

interface GameContextValue {
  games: GameItem[];
  gamesLoading: boolean;
  selectedGameId: string | null;
  setSelectedGameId: (id: string) => void;
  manifest: Manifest | null;
  manifestLoading: boolean;
  manifestError: Error | null;
}

const GameContext = createContext<GameContextValue | null>(null);

export function GameProvider({ children }: { children: ReactNode }) {
  const { data: games = [], isLoading: gamesLoading } = useQuery({
    queryKey: ["games"],
    queryFn: fetchGames,
  });

  const [pickedGameId, setPickedGameId] = useState<string | null>(null);
  const selectedGameId =
    pickedGameId && games.some((g) => g.id === pickedGameId)
      ? pickedGameId
      : (games[0]?.id ?? null);

  const {
    data: manifest = null,
    isLoading: manifestLoading,
    error: manifestError,
  } = useQuery({
    queryKey: ["manifest", selectedGameId],
    queryFn: () => fetchManifest(selectedGameId!),
    enabled: Boolean(selectedGameId),
  });

  return (
    <GameContext.Provider
      value={{
        games,
        gamesLoading,
        selectedGameId,
        setSelectedGameId: setPickedGameId,
        manifest,
        manifestLoading,
        manifestError: manifestError instanceof Error ? manifestError : null,
      }}
    >
      {children}
    </GameContext.Provider>
  );
}

export function useGameContext(): GameContextValue {
  const ctx = useContext(GameContext);
  if (!ctx) {
    throw new Error("useGameContext 必须在 GameProvider 内使用");
  }
  return ctx;
}

export function useOptionalGameContext(): GameContextValue | null {
  return useContext(GameContext);
}
