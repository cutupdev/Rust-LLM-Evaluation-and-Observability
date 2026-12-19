"use client";

import { FormEvent, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

type Run = { id: string; status: string; mode: string; created_at: string; summary: { mean_score?: number } };

export default function EvaluationsPage() {
  const client = useQueryClient();
  const [input, setInput] = useState("What is the capital of France?");
  const [output, setOutput] = useState("Paris");
  const query = useQuery({
    queryKey: ["evaluations"],
    queryFn: () => api<{ items: Run[] }>(withProject("/api/v1/evaluations")),
  });
  const mutation = useMutation({
    mutationFn: () =>
      api(withProject("/api/v1/evaluations"), {
        method: "POST",
        body: JSON.stringify({
          input,
          output,
          expected_output: output,
          metrics: ["exact_match", "rouge_l", "token_f1"],
          config: { enable_judge: true, pass_threshold: 0.6 },
        }),
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["evaluations"] }),
  });

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    mutation.mutate();
  }

  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const items = query.data?.items ?? [];

  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">Evaluations</h1>
      <form onSubmit={onSubmit} className="card space-y-3">
        <input className="input" value={input} onChange={(e) => setInput(e.target.value)} aria-label="Evaluation input" />
        <input className="input" value={output} onChange={(e) => setOutput(e.target.value)} aria-label="Evaluation output" />
        <button className="btn" type="submit">Run evaluation</button>
      </form>
      {items.length === 0 ? (
        <EmptyState label="No evaluation runs yet." />
      ) : (
        <div className="card space-y-2">
          {items.map((run) => (
            <div key={run.id} className="flex justify-between border-b border-slate-800 py-2 text-sm">
              <span>{run.mode} · {run.status}</span>
              <span>{run.summary?.mean_score?.toFixed?.(2) ?? "-"}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
