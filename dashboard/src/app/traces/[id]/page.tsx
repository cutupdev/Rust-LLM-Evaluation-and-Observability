"use client";

import { useQuery } from "@tanstack/react-query";
import { useParams } from "next/navigation";
import { api, withProject } from "@/lib/api";
import { ErrorState, LoadingState } from "@/components/states";

type Span = {
  id: string;
  parent_span_id?: string;
  name: string;
  kind: string;
  duration_ms?: number;
  input_tokens?: number;
  output_tokens?: number;
  estimated_cost?: string;
  error?: string;
  input?: unknown;
  output?: unknown;
};

export default function TraceDetailPage() {
  const params = useParams<{ id: string }>();
  const query = useQuery({
    queryKey: ["trace", params.id],
    queryFn: () => api<{ trace: { name: string; status: string }; spans: Span[] }>(withProject(`/api/v1/traces/${params.id}`)),
  });
  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const spans = query.data?.spans ?? [];
  const max = Math.max(...spans.map((span) => span.duration_ms ?? 1), 1);
  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">{query.data?.trace.name}</h1>
      <div className="card space-y-3">
        <div className="text-sm text-slate-400">Span tree and waterfall</div>
        {spans.map((span) => (
          <div key={span.id} className="space-y-1" style={{ marginLeft: span.parent_span_id ? 24 : 0 }}>
            <div className="flex justify-between text-sm">
              <span>{span.name} · {span.kind}</span>
              <span>{span.duration_ms ?? 0} ms</span>
            </div>
            <div className="h-2 rounded bg-slate-800">
              <div className="h-2 rounded bg-sky-400" style={{ width: `${((span.duration_ms ?? 1) / max) * 100}%` }} />
            </div>
            <pre className="overflow-x-auto rounded bg-slate-950 p-2 text-xs text-slate-300">
              {JSON.stringify({ input: span.input, output: span.output, tokens: [span.input_tokens, span.output_tokens], cost: span.estimated_cost, error: span.error }, null, 2)}
            </pre>
          </div>
        ))}
      </div>
    </div>
  );
}
