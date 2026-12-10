// 给 fetch 包一层：有会话 token 就带 Authorization: Bearer。原生 app 没有 Cookie，白天命令靠它认人。

export type FetchFn = (url: string, init?: RequestInit) => Promise<Response>;

export function bearerFetch(inner: FetchFn, getToken: () => string | null): FetchFn {
  return (url, init) => {
    const token = getToken();
    if (!token) return inner(url, init);
    const headers = { ...((init?.headers as Record<string, string> | undefined) ?? {}), authorization: `Bearer ${token}` };
    return inner(url, { ...init, headers });
  };
}
