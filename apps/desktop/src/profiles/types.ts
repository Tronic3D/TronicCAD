// Manufacturer profiles as the backend sends them (crate tronic-profiles).
import type { DesignRules } from "../pcb/types";

/** A value of a profile, in millimetres, with the words of its source. */
export interface ProfileValue {
  mm: number;
  quote?: string | null;
}

export type RuleKey =
  | "min_clearance"
  | "min_track_width"
  | "track_width"
  | "via_drill"
  | "via_diameter"
  | "min_drill"
  | "max_drill"
  | "min_annular_ring"
  | "min_via_drill"
  | "min_via_annular_ring"
  | "min_hole_spacing"
  | "edge_clearance"
  | "mask_margin";

export interface Profile {
  format: number;
  id: string;
  revision: number;
  name: string;
  manufacturer: string;
  source: string;
  retrieved: string;
  reviewed: boolean;
  layers?: number | null;
  thickness?: ProfileValue | null;
  thicknesses?: number[];
  rules: Partial<Record<RuleKey, ProfileValue>>;
}

export interface AppliedProfile {
  id: string;
  name: string;
  manufacturer: string;
  source: string;
  retrieved: string;
  revision: number;
  builtin: boolean;
  reviewed: boolean;
  rules: DesignRules;
  layers: number | null;
  thickness: number | null;
}

export interface ProfileStatus {
  applied: AppliedProfile;
  /** Rules, layers or thickness were changed by hand afterwards. */
  changed: boolean;
  /** A newer revision of the profile is available. */
  update: number | null;
  /** The profile is no longer available. */
  missing: boolean;
}

export interface ProfileEntry {
  profile: Profile;
  builtin: boolean;
}

export interface ProfileList {
  profiles: ProfileEntry[];
  broken: { file: string; error: { code: string; params: Record<string, string> } }[];
  status: ProfileStatus | null;
}

/** One line of the preview: lengths in nanometres, layers as a count. */
export interface ProfileChange {
  key: RuleKey | "layers" | "thickness";
  old: number | null;
  new: number | null;
  origin: "profile" | "adjusted" | "not_stated";
}

export interface ProfilePlan {
  changes: ProfileChange[];
  applied: AppliedProfile;
}

export interface OwnProfileDetails {
  name: string;
  manufacturer: string;
  source: string;
  retrieved: string;
}
