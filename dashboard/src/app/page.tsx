"use client";

import { useQuery } from "@tanstack/react-query";
import { Bar, BarChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { api, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

type Overview = {
  total_requests: number;
  average_evaluation_score: number;
  hallucination_rate: number;
  failure_rate: number;
  p50_latency_ms: number;
  p95_latency_ms: number;
  p99_latency_ms: number;
  total_tokens: number;
  estimated_cost: string;
  model_usage: { model: string; requests: number }[];
};

export default function OverviewPage() {
  const query = useQuery({
    queryKey: ["overview"],
    queryFn: () => api<Overview>(withProject("/api/v1/analytics/overview")),
  });

  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const data = query.data;
  if (!data) return <EmptyState label="No analytics yet." />;

  const cards = [
    ["Requests", data.total_requests],
    ["Avg score", data.average_evaluation_score.toFixed(2)],
    ["Hallucination rate", data.hallucination_rate.toFixed(2)],
    ["Failure rate", data.failure_rate.toFixed(2)],
    ["P50 / P95 / P99", `${data.p50_latency_ms.toFixed(0)} / ${data.p95_latency_ms.toFixed(0)} / ${data.p99_latency_ms.toFixed(0)} ms`],
    ["Tokens", data.total_tokens],
    ["Estimated cost", data.estimated_cost],
  ];

  return (
    <div className="space-y-6">
      <h1 className="text-2xl font-semibold">Overview</h1>
      <div className="grid gap-4 md:grid-cols-3">
        {cards.map(([label, value]) => (
          <div key={label} className="card">
            <div className="text-sm text-slate-400">{label}</div>
            <div className="mt-2 text-2xl font-semibold">{value}</div>
          </div>
        ))}
      </div>
      <div className="card h-72">
        <div className="mb-3 text-sm text-slate-400">Model usage</div>
        {data.model_usage.length === 0 ? (
          <EmptyState label="No model usage recorded yet." />
        ) : (
          <ResponsiveContainer width="100%" height="90%">
            <BarChart data={data.model_usage}>
              <XAxis dataKey="model" stroke="#94a3b8" />
              <YAxis stroke="#94a3b8" />
              <Tooltip />
              <Bar dataKey="requests" fill="#38bdf8" />
            </BarChart>
          </ResponsiveContainer>
        )}
      </div>
    </div>
  );
}
