import { createRouter, createWebHashHistory } from "vue-router";

// Each route's `meta.title` feeds the breadcrumb trail (Modrinth-style back button, see App.vue).
export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "home", component: () => import("./pages/Home.vue"), meta: { title: "Home" } },
    { path: "/discover", name: "discover", component: () => import("./pages/Discover.vue"), meta: { title: "Discover" } },
    { path: "/instances", name: "instances", component: () => import("./pages/Instances.vue"), meta: { title: "Instances" } },
    { path: "/instances/:id", name: "instance", component: () => import("./pages/InstanceDetail.vue"), meta: { title: "Instance" } },
    { path: "/project/:id", name: "project", component: () => import("./pages/Project.vue"), meta: { title: "Project" } },
    { path: "/settings", name: "settings", component: () => import("./pages/Settings.vue"), meta: { title: "Settings" } },
    { path: "/seedmap", name: "seedmap", component: () => import("./pages/SeedMap.vue"), meta: { title: "Seed Map" } },
  ],
});
