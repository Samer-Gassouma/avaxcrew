# syntax=docker/dockerfile:1

# MERCURY frontend: Next.js 15 standalone container.
# Build-time public env (baked into client bundles) comes from ARG:
#   docker build --build-arg NEXT_PUBLIC_API_URL=http://localhost:8000 .

############################
# Stage 1: install dependencies
############################
FROM node:22-alpine AS deps
WORKDIR /app

COPY package*.json ./
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi

############################
# Stage 2: production build
############################
FROM node:22-alpine AS builder
WORKDIR /app

COPY --from=deps /app/node_modules ./node_modules
COPY . .

# Enable Next.js standalone output unless the project already sets its own
# next config (the frontend track may add next.config.* later).
RUN if [ ! -f next.config.js ] && [ ! -f next.config.mjs ] && [ ! -f next.config.ts ]; then \
      printf '%s\n' \
        '/** @type {import("next").NextConfig} */' \
        'const nextConfig = { output: "standalone" };' \
        'export default nextConfig;' > next.config.mjs; \
    fi

# Ensure the public dir exists so the runner stage COPY always succeeds.
RUN mkdir -p public

ARG NEXT_PUBLIC_API_URL
ENV NEXT_PUBLIC_API_URL=$NEXT_PUBLIC_API_URL

RUN npm run build

############################
# Stage 3: standalone runtime
############################
FROM node:22-alpine AS runner
WORKDIR /app

ENV NODE_ENV=production
ENV HOSTNAME=0.0.0.0
ENV PORT=3000

RUN addgroup -S nodejs && adduser -S nextjs -G nodejs

COPY --from=builder /app/public ./public
COPY --from=builder --chown=nextjs:nodejs /app/.next/standalone ./
COPY --from=builder --chown=nextjs:nodejs /app/.next/static ./.next/static

USER nextjs

EXPOSE 3000

CMD ["node", "server.js"]
