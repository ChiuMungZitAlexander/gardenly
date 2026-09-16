# 服务端镜像。Railway 看到仓库根目录的 Dockerfile 就用它构建。
# 镜像里有 server（启动时自动建表）和 garden-admin（导入花和数值、建测试账号），外加 content/。
#
# 本地试：docker build -t gardenly . && docker run --rm -e DATABASE_URL=… -p 8080:8080 gardenly

FROM rust:1.97-slim-trixie AS chef
RUN cargo install cargo-chef --locked --version 0.1.78
WORKDIR /app

# 先只编依赖：代码改了、依赖没变时，这一层可以直接用缓存
FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json -p server -p garden-admin
COPY . .
RUN cargo build --release -p server -p garden-admin

# 运行时不需要系统证书：连数据库的 TLS 用的是编进程序里的根证书
FROM debian:trixie-slim
RUN useradd --system --no-create-home garden
WORKDIR /app
COPY --from=builder /app/target/release/server /app/target/release/garden-admin /usr/local/bin/
COPY content ./content
USER garden
ENV RUST_LOG=info PORT=8080
EXPOSE 8080
CMD ["server"]
