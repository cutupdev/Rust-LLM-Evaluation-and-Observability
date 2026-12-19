const API = process.env.NEXT_PUBLIC_API_BASE_URL ?? "http://127.0.0.1:8080";

export type Session = {
  access_token: string;
  refresh_token: string;
  organisation_id: string;
  user: { email: string; display_name: string };
};

export function getToken(): string | null {
  if (typeof window === "undefined") return null;
  return localStorage.getItem("access_token");
}

export function getProjectId(): string | null {
  if (typeof window === "undefined") return null;
  return localStorage.getItem("project_id");
}

export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const token = getToken();
  const headers = new Headers(init.headers);
  headers.set("content-type", "application/json");
  if (token) headers.set("authorization", `Bearer ${token}`);
  const response = await fetch(`${API}${path}`, { ...init, headers });
  if (!response.ok) {
    const body = await response.text();
    throw new Error(body || response.statusText);
  }
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return text ? (JSON.parse(text) as T) : (undefined as T);
}

export function withProject(path: string): string {
  const projectId = getProjectId();
  if (!projectId) return path;
  return path.includes("?") ? `${path}&project_id=${projectId}` : `${path}?project_id=${projectId}`;
}
