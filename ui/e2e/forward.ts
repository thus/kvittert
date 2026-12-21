import { connect, createServer, type Server, type Socket } from 'node:net'

/**
 * Passes on connections to ports on loopback, which the browsers reach the stack by, to where it
 * is, as E2E_FORWARD has it: "8391=app:8080 5606=dex:5606". For tests run in a container on the
 * stack's network (compose.test.yaml), where its *.localhost hosts are this loopback, not the
 * host's. Nothing without E2E_FORWARD, as on the host. Returns what stops it.
 */
export default async function forward(): Promise<() => void> {
  const rules = (process.env.E2E_FORWARD ?? '').split(/\s+/).filter(Boolean)
  const sockets = new Set<Socket>()
  const servers = await Promise.all(
    rules.map((rule) => {
      const [, port, host, to] = /^(\d+)=([^:]+):(\d+)$/.exec(rule) ?? []
      if (!port || !host || !to) throw new Error(`E2E_FORWARD: "${rule}" is not port=host:port`)
      const server = createServer((socket) => {
        const onward = connect(Number(to), host)
        for (const end of [socket, onward]) {
          sockets.add(end)
          end.on('close', () => sockets.delete(end))
        }
        socket.on('error', () => onward.destroy())
        onward.on('error', () => socket.destroy())
        socket.pipe(onward).pipe(socket)
      })
      return new Promise<Server>((resolve, reject) => {
        server.once('error', reject)
        server.listen(Number(port), '127.0.0.1', () => {
          resolve(server)
        })
      })
    }),
  )
  return () => {
    for (const server of servers) server.close()
    for (const socket of sockets) socket.destroy()
  }
}
