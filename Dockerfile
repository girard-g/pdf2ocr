# Multi-stage build for pdf2png-api
# Stage 1: Builder - compile Rust binary with optimizations
FROM rust:latest AS builder

# Install build dependencies for pdfium
RUN apt-get update && apt-get install -y \
    libclang-dev \
    wget \
    && rm -rf /var/lib/apt/lists/*

# Create app directory
WORKDIR /app

# Copy source code
COPY Cargo.toml Cargo.lock ./
COPY src ./src

# Build the application with optimizations
RUN cargo build --release --locked

# Download pdfium library for runtime
RUN wget -q https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-linux-x64.tgz && \
    tar -xzf pdfium-linux-x64.tgz && \
    rm pdfium-linux-x64.tgz

# Stage 2: Runtime - minimal image with only what's needed
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libgcc-s1 \
    libstdc++6 \
    wget \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user for security
RUN useradd -m -u 1000 -s /bin/bash appuser

# Create app directory
WORKDIR /app

# Copy pdfium library from builder
COPY --from=builder /app/lib/libpdfium.so /usr/local/lib/libpdfium.so
RUN ldconfig

# Copy binary from builder
COPY --from=builder /app/target/release/pdf2png-api /usr/local/bin/pdf2png-api

# Change ownership to non-root user
RUN chown -R appuser:appuser /app

# Switch to non-root user
USER appuser

# Expose port
EXPOSE 3000

# Add health check
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD ["/bin/sh", "-c", "wget --no-verbose --tries=1 --spider http://localhost:3000/health || exit 1"]

# Add metadata labels
LABEL org.opencontainers.image.title="pdf2png-api"
LABEL org.opencontainers.image.description="REST API for converting PDF files to PNG images"
LABEL org.opencontainers.image.version="0.1.0"
LABEL org.opencontainers.image.authors="Guillaume"

# Run the application
CMD ["pdf2png-api"]
