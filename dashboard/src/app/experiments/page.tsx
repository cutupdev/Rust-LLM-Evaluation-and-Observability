"use client";

import { useQuery } from "@tanstack/react-query";
import { CartesianGrid, ResponsiveContainer, Scatter, ScatterChart, Tooltip, XAxis, YAxis } from "recharts";
import { api, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

type Experiment = {
  id: string;
  name: string;
  status: string;
  estimated_cost: string;
  aggregate_scores: { mean?: number };
  latency_stats: { p95?: number };
};

export default function ExperimentsPage() {
  const query = useQuery({
    queryKey: ["experiments"],
    queryFn: () => api<Experiment[]>(withProject("/api/v1/experiments")),
  });
  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const items = query.data ?? [];
  const scatter = items.map((item) => ({
    name: item.name,
    quality: item.aggregate_scores?.mean ?? 0,
    latency: item.latency_stats?.p95 ?? 0,
    cost: Number(item.estimated_cost ?? 0),
  }));
  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">Experiments</h1>
      {items.length === 0 ? (
        <EmptyState label="No experiments yet. Create a dataset version, then start an experiment through the API." />
      ) : (
        <>
          <div className="card space-y-2">
            {items.map((item) => (
              <div key={item.id} className="flex justify-between text-sm">
                <span>{item.name}</span>
                <span>{item.status} · quality {item.aggregate_scores?.mean?.toFixed?.(2) ?? "-"}</span>
              </div>
            ))}
          </div>
          <div className="grid gap-4 md:grid-cols-2">
            <div className="card h-72">
              <div className="mb-2 text-sm text-slate-400">Quality vs latency</div>
              <ResponsiveContainer width="100%" height="90%">
                <ScatterChart>
                  <CartesianGrid stroke="#1e293b" />
                  <XAxis dataKey="latency" name="p95" stroke="#94a3b8" />
                  <YAxis dataKey="quality" name="quality" stroke="#94a3b8" />
                  <Tooltip />
                  <Scatter data={scatter} fill="#38bdf8" />
                </ScatterChart>
              </ResponsiveContainer>
            </div>
            <div className="card h-72">
              <div className="mb-2 text-sm text-slate-400">Quality vs cost</div>
              <ResponsiveContainer width="100%" height="90%">
                <ScatterChart>
                  <CartesianGrid stroke="#1e293b" />
                  <XAxis dataKey="cost" name="cost" stroke="#94a3b8" />
                  <YAxis dataKey="quality" name="quality" stroke="#94a3b8" />
                  <Tooltip />
                  <Scatter data={scatter} fill="#a78bfa" />
                </ScatterChart>
              </ResponsiveContainer>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
