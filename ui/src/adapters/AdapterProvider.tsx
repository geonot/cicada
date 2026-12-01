import type { ReactNode } from "react";
import type { CoreAdapter } from "./core";
import type { PlatformAdapter } from "./platform";
import { AdapterContext } from "./hooks";

export interface AdapterProviderProps {
  core: CoreAdapter;
  platform: PlatformAdapter;
  children: ReactNode;
}

export function AdapterProvider({ core, platform, children }: AdapterProviderProps) {
  return <AdapterContext.Provider value={{ core, platform }}>{children}</AdapterContext.Provider>;
}
