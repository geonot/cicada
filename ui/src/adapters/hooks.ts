import { createContext, useContext } from "react";
import type { CoreAdapter } from "./core";
import type { PlatformAdapter } from "./platform";

export interface Adapters {
  core: CoreAdapter;
  platform: PlatformAdapter;
}

export const AdapterContext = createContext<Adapters | null>(null);

export function useAdapters(): Adapters {
  const ctx = useContext(AdapterContext);
  if (!ctx) {
    throw new Error("useAdapters must be used inside <AdapterProvider>");
  }
  return ctx;
}

export function useCore(): CoreAdapter {
  return useAdapters().core;
}

export function usePlatform(): PlatformAdapter {
  return useAdapters().platform;
}
