import type { NextConfig } from "next";

// Export statique : Cloudflare Pages sert le dossier `out/` tel quel.
const nextConfig: NextConfig = {
  output: "export",
  trailingSlash: true,
  images: { unoptimized: true },
};

export default nextConfig;
