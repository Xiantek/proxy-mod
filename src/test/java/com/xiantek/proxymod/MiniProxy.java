package com.xiantek.proxymod;

import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * A small real proxy server (SOCKS5, SOCKS4/4a and HTTP CONNECT) that records the requested
 * destinations but always relays to one fixed backend, so tests can use public-looking addresses.
 */
final class MiniProxy implements AutoCloseable {
    final List<String> targets = new CopyOnWriteArrayList<>();
    private final ServerSocket server;
    private final int backendPort;
    private final String username;
    private final String password;
    /** When set, only this protocol is understood and everything else is hung up on. */
    volatile ProxyType only;
    /** Ignore other protocols instead of hanging up. */
    volatile boolean silent;
    volatile String lastUsername;

    MiniProxy(int port, int backendPort, String username, String password) throws IOException {
        this.server = new ServerSocket(port, 50, InetAddress.getLoopbackAddress());
        this.backendPort = backendPort;
        this.username = username;
        this.password = password;
        Thread.ofVirtual().start(() -> {
            while (!server.isClosed()) {
                try {
                    Socket client = server.accept();
                    Thread.ofVirtual().start(() -> handle(client));
                } catch (IOException e) {
                    return;
                }
            }
        });
    }

    /** Usage: MiniProxy port backendPort [username password] */
    public static void main(String[] args) throws Exception {
        boolean auth = args.length > 2;
        MiniProxy proxy = new MiniProxy(Integer.parseInt(args[0]), Integer.parseInt(args[1]),
                auth ? args[2] : null, auth ? args[3] : null);
        int seen = 0;
        while (true) {
            for (; seen < proxy.targets.size(); seen++) {
                System.out.println("PROXIED " + proxy.targets.get(seen));
            }
            Thread.sleep(100);
        }
    }

    int port() {
        return server.getLocalPort();
    }

    @Override
    public void close() throws IOException {
        server.close();
    }

    private void handle(Socket client) {
        try (client) {
            DataInputStream in = new DataInputStream(client.getInputStream());
            OutputStream out = client.getOutputStream();
            int first = in.readUnsignedByte();
            ProxyType spoken = first == 5 ? ProxyType.SOCKS5 : first == 4 ? ProxyType.SOCKS4 : ProxyType.HTTP;
            if (only != null && only != spoken) {
                if (silent) {
                    in.readAllBytes();
                }
                return;
            }
            boolean accepted = switch (first) {
                case 5 -> socks5(in, out);
                case 4 -> socks4(in, out);
                default -> http((char) first, in, out);
            };
            if (!accepted) {
                return;
            }
            try (Socket backend = new Socket(InetAddress.getLoopbackAddress(), backendPort)) {
                Thread upstream = Thread.ofVirtual().start(() -> pipe(in, backend));
                pipe(backend.getInputStream(), client);
                upstream.join();
            }
        } catch (IOException | InterruptedException e) {
            // The client went away.
        }
    }

    private static void pipe(InputStream in, Socket to) {
        try {
            in.transferTo(to.getOutputStream());
            to.shutdownOutput();
        } catch (IOException e) {
            // The other side went away.
        }
    }

    private boolean socks5(DataInputStream in, OutputStream out) throws IOException {
        in.readNBytes(in.readUnsignedByte());
        if (username == null) {
            out.write(new byte[]{5, 0});
        } else {
            out.write(new byte[]{5, 2});
            in.readUnsignedByte();
            String user = string(in, in.readUnsignedByte());
            lastUsername = user;
            String pass = string(in, in.readUnsignedByte());
            boolean ok = username.equals(user) && password.equals(pass);
            out.write(new byte[]{1, (byte) (ok ? 0 : 1)});
            if (!ok) {
                return false;
            }
        }
        in.readNBytes(3);
        String host = switch (in.readUnsignedByte()) {
            case 1 -> InetAddress.getByAddress(in.readNBytes(4)).getHostAddress();
            case 3 -> string(in, in.readUnsignedByte());
            default -> InetAddress.getByAddress(in.readNBytes(16)).getHostAddress();
        };
        targets.add(host + ":" + in.readUnsignedShort());
        out.write(new byte[]{5, 0, 0, 1, 0, 0, 0, 0, 0, 0});
        return true;
    }

    private boolean socks4(DataInputStream in, OutputStream out) throws IOException {
        in.readUnsignedByte();
        int port = in.readUnsignedShort();
        byte[] ip = in.readNBytes(4);
        String user = zeroTerminated(in);
        boolean hostname = ip[0] == 0 && ip[1] == 0 && ip[2] == 0 && ip[3] != 0;
        String host = hostname ? zeroTerminated(in) : InetAddress.getByAddress(ip).getHostAddress();
        boolean ok = username == null || username.equals(user);
        out.write(new byte[]{0, (byte) (ok ? 90 : 91), 0, 0, 0, 0, 0, 0});
        if (ok) {
            targets.add(host + ":" + port);
        }
        return ok;
    }

    private boolean http(char first, DataInputStream in, OutputStream out) throws IOException {
        StringBuilder head = new StringBuilder().append(first);
        while (head.indexOf("\r\n\r\n") < 0) {
            head.append((char) in.readUnsignedByte());
        }
        if (!head.toString().startsWith("CONNECT ")) {
            out.write("HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n".getBytes(StandardCharsets.US_ASCII));
            return false;
        }
        String expected = "Basic " + Base64.getEncoder().encodeToString((username + ":" + password).getBytes(StandardCharsets.UTF_8));
        boolean ok = username == null || head.toString().contains(expected);
        if (ok) {
            targets.add(head.toString().split(" ")[1]);
        }
        String reply = ok ? "HTTP/1.1 200 OK\r\n\r\n"
                : "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\n\r\n";
        out.write(reply.getBytes(StandardCharsets.US_ASCII));
        return ok;
    }

    private static String string(DataInputStream in, int length) throws IOException {
        return new String(in.readNBytes(length), StandardCharsets.UTF_8);
    }

    private static String zeroTerminated(DataInputStream in) throws IOException {
        StringBuilder text = new StringBuilder();
        for (int c = in.readUnsignedByte(); c != 0; c = in.readUnsignedByte()) {
            text.append((char) c);
        }
        return text.toString();
    }
}
