import { bambuApi } from "./bambu";
import { featuresApi } from "./features";
import { panelApi } from "./panel";
import { shellApi } from "./shell";

export { desktop } from "./client";

export const api = {
  ...featuresApi,
  ...bambuApi,
  ...panelApi,
  ...shellApi,
};
