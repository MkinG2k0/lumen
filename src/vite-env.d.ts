/// <reference types="vite/client" />

import "react";

declare module "react" {
  interface CSSProperties {
    "--fill"?: string;
    "--glass-zoom"?: string | number;
  }
}
