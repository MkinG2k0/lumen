import type { FeatureId, Features } from "@shared/model/types";

export interface FeaturePickProps {
  id: FeatureId;
  label: string;
  on: boolean;
  className?: string;
  onToggle: (id: FeatureId) => void;
}

export interface WelcomeViewProps {
  busy?: boolean;
  features: Features;
  className?: string;
  onNext: () => void;
  onToggle: (id: FeatureId) => void;
}
