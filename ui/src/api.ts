// Typed wrappers over the Tauri commands in src-tauri/src/lib.rs. One function per command.
import { invoke } from "@tauri-apps/api/core";

export interface Hit {
  id: string;
  title: string;
  desc: string;
  author: string;
  downloads: number;
  ptype: string;
  icon: string;
}

export const searchProjects = (q: string, ptype: string, mc: string | null, loaders: string[]) =>
  invoke<Hit[]>("search_projects", { q, ptype, mc, loaders });
