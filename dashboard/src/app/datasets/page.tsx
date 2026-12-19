"use client";

import { FormEvent, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

type Dataset = { id: string; name: string; description?: string; tags: string[] };

export default function DatasetsPage() {
  const client = useQueryClient();
  const [name, setName] = useState("New dataset");
  const query = useQuery({
    queryKey: ["datasets"],
    queryFn: () => api<Dataset[]>(withProject("/api/v1/datasets")),
  });
  const create = useMutation({
    mutationFn: () =>
      api(withProject("/api/v1/datasets"), {
        method: "POST",
        body: JSON.stringify({ name, description: "Created from dashboard", tags: ["dashboard"] }),
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["datasets"] }),
  });

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    create.mutate();
  }

  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const items = query.data ?? [];
  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">Datasets</h1>
      <form onSubmit={onSubmit} className="card flex gap-2">
        <input className="input" value={name} onChange={(e) => setName(e.target.value)} aria-label="Dataset name" />
        <button className="btn" type="submit">Create</button>
      </form>
      {items.length === 0 ? (
        <EmptyState label="No datasets yet." />
      ) : (
        <div className="grid gap-3">
          {items.map((dataset) => (
            <div key={dataset.id} className="card">
              <div className="font-medium">{dataset.name}</div>
              <div className="text-sm text-slate-400">{dataset.description}</div>
              <div className="mt-2 text-xs text-slate-500">{dataset.tags.join(", ")}</div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
