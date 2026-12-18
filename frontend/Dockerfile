# syntax=docker/dockerfile:1

# MERCURY frontend: Next.js 15 standalone container.
# Build from repo root so ../shared/types.ts is inside the build context:
#   docker build -f frontend/Dockerfile --build-arg NEXT_PUBLIC_API_URL=http://localhost:8000 .

############################
# Stage 1: install dependencies
############################
FROM node:22-alpine AS deps
WORKDIR /repo/frontend

COPY frontend/package*.json ./
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi

############################
# Stage 2: production build
############################
FROM node:22-alpine AS builder
WORKDIR /repo/frontend

COPY --from=deps /repo/frontend/node_modules ./node_modules
COPY shared /repo/shared
COPY frontend /repo/frontend

RUN if [ ! -f next.config.js ] && [ ! -f next.config.mjs ] && [ ! -f next.config.ts ]; then \
      printf '%s\n' \
        '/** @type {import("next").NextConfig} */' \
        'const nextConfig = { output: "standalone" };' \
        'export default nextConfig;' > next.config.mjs; \
    fi

RUN mkdir -p public

ARG NEXT_PUBLIC_API_URL
ENV NEXT_PUBLIC_API_URL=$NEXT_PUBLIC_API_URL

RUN npm run build

# Normalize standalone output layout regardless of monorepo tracing root
RUN mkdir -p /standalone-out && \
    if [ -f .next/standalone/frontend/server.js ]; then \
      cp -r .next/standalone/frontend/. /standalone-out/ && \
      cp -r .next/standalone/node_modules /standalone-out/ 2>/dev/null || true; \
    else \
      cp -r .next/standalone/. /standalone-out/; \
    fi && \
    mkdir -p /standalone-out/.next && \
    cp -r .next/static /standalone-out/.next/static && \
    cp -r public /standalone-out/public

############################
# Stage 3: standalone runtime
############################
FROM node:22-alpine AS runner
WORKDIR /app

ENV NODE_ENV=production
ENV HOSTNAME=0.0.0.0
ENV PORT=3000

RUN addgroup -S nodejs && adduser -S nextjs -G nodejs

COPY --from=builder --chown=nextjs:nodejs /standalone-out ./

USER nextjs

EXPOSE 3000

CMD ["node", "server.js"]
