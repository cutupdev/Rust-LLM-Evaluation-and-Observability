"use client";

import { useQuery } from "@tanstack/react-query";
import { api, getProjectId, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

export default function SettingsPage() {
  const projectId = getProjectId();
  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api<{ items: { id: string; name: string }[] }>("/api/v1/projects") });
  const keys = useQuery({
    queryKey: ["keys", projectId],
    enabled: Boolean(projectId),
    queryFn: () => api<{ prefix: string; name: string }[]>(`/api/v1/projects/${projectId}/api-keys`),
  });
  const prompts = useQuery({ queryKey: ["prompts"], queryFn: () => api<{ id: string; name: string }[]>(withProject("/api/v1/prompts")) });
  const alerts = useQuery({
    queryKey: ["alerts", projectId],
    enabled: Boolean(projectId),
    queryFn: () => api<{ name: string; kind: string }[]>(`/api/v1/projects/${projectId}/alerts`),
  });

  if (projects.isLoading) return <LoadingState />;
  if (projects.error) return <ErrorState error={projects.error} />;

  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">Settings</h1>
      <section className="card">
        <h2 className="mb-2 font-medium">Projects</h2>
        {(projects.data?.items ?? []).map((project) => (
          <div key={project.id} className="text-sm">{project.name}</div>
        ))}
      </section>
      <section className="card">
        <h2 className="mb-2 font-medium">API keys</h2>
        {keys.data?.length ? keys.data.map((key) => <div key={key.prefix} className="text-sm">{key.name} · {key.prefix}…</div>) : <EmptyState label="No API keys visible for this role." />}
      </section>
      <section className="card">
        <h2 className="mb-2 font-medium">Prompts</h2>
        {prompts.data?.length ? prompts.data.map((prompt) => <div key={prompt.id}>{prompt.name}</div>) : <EmptyState label="No prompts yet." />}
      </section>
      <section className="card">
        <h2 className="mb-2 font-medium">Alerts</h2>
        {alerts.data?.length ? alerts.data.map((alert) => <div key={alert.name}>{alert.name} · {alert.kind}</div>) : <EmptyState label="No alert rules yet." />}
      </section>
    </div>
  );
}
