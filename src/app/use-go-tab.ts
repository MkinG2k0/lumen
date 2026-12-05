import { useCallback } from "react";
import { useNavigate } from "react-router";

import type { Mode } from "@shared/model/types";
import { tabPath } from "./paths";

export function useGoTab() {
  const navigate = useNavigate();
  return useCallback(
    (mode: Mode) => {
      navigate(tabPath(mode));
    },
    [navigate],
  );
}
