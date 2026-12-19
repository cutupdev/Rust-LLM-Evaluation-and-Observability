FROM node:22-bookworm-slim AS builder
WORKDIR /app
COPY package.json package-lock.json* ./
RUN npm install
COPY . .
RUN npm run build

FROM node:22-bookworm-slim
WORKDIR /app
ENV NODE_ENV=production
RUN useradd --system --create-home --uid 10001 appuser
COPY --from=builder /app ./
USER appuser
EXPOSE 3000
CMD ["npm", "run", "start"]
