"use client";

import { FormEvent, useState } from "react";
import { useRouter } from "next/navigation";
import { api, Session } from "@/lib/api";

export default function LoginPage() {
  const router = useRouter();
  const [email, setEmail] = useState("demo@example.local");
  const [password, setPassword] = useState("demo-password-change-me");
  const [error, setError] = useState<string | null>(null);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    try {
      const session = await api<Session>("/api/v1/auth/login", {
        method: "POST",
        body: JSON.stringify({ email, password }),
      });
      localStorage.setItem("access_token", session.access_token);
      localStorage.setItem("refresh_token", session.refresh_token);
      const projects = await api<{ items: { id: string }[] }>("/api/v1/projects");
      if (projects.items[0]) localStorage.setItem("project_id", projects.items[0].id);
      router.push("/");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Login failed");
    }
  }

  return (
    <div className="mx-auto flex min-h-screen max-w-md items-center p-6">
      <form onSubmit={onSubmit} className="card w-full space-y-4">
        <h1 className="text-2xl font-semibold">Sign in</h1>
        <p className="text-sm text-slate-400">Demo mode uses the seeded local account.</p>
        <input className="input" value={email} onChange={(e) => setEmail(e.target.value)} aria-label="Email" />
        <input className="input" type="password" value={password} onChange={(e) => setPassword(e.target.value)} aria-label="Password" />
        {error && <div className="text-sm text-rose-300">{error}</div>}
        <button className="btn w-full" type="submit">Continue</button>
      </form>
    </div>
  );
}
