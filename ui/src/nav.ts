// Breadcrumb trail + back / forward, like the egui top bar. Dock destinations reset the trail.
import { reactive } from "vue";
import type { Router } from "vue-router";
import { app } from "./app";

interface Crumb { path: string; name: string; label: string }
const ROOTS = new Set(["home", "discover", "instances", "seedmap", "skins"]);

export const trail = reactive({ list: [] as Crumb[], fwd: [] as Crumb[] });
let silent = false;

export function labelOf(name: string, params: Record<string, unknown>, query: Record<string, unknown>, title: string): string {
  if (name === "instance") return app.instances.find((i) => i.id === params.id)?.name ?? "Instance";
  if (name === "project") return String(query.title ?? "") || "Project";
  return title;
}

export function setupNav(router: Router) {
  router.afterEach((to) => {
    if (silent) {
      silent = false;
      return;
    }
    const c: Crumb = { path: to.fullPath, name: String(to.name), label: labelOf(String(to.name), to.params, to.query, String(to.meta.title ?? "")) };
    if (ROOTS.has(c.name)) {
      trail.list = [c];
    } else if (trail.list[trail.list.length - 1]?.path !== c.path) {
      trail.list.push(c);
    }
    trail.fwd = [];
  });

  const go = (c: Crumb) => {
    silent = true;
    void router.push(c.path);
  };
  return {
    back() {
      if (trail.list.length < 2) return;
      const cur = trail.list.pop()!;
      trail.fwd.push(cur);
      go(trail.list[trail.list.length - 1]);
    },
    forward() {
      const c = trail.fwd.pop();
      if (!c) return;
      trail.list.push(c);
      go(c);
    },
    jump(i: number) {
      const rest = trail.list.splice(i + 1);
      trail.fwd = rest.reverse();
      go(trail.list[i]);
    },
  };
}
