package main

import (
	"crypto/tls"
	"fmt"
	"log"
	"net"
	"net/http"
	"net/http/httptest"
	"os"

	"github.com/quic-go/quic-go/http3"
)

func main() {
	if len(os.Args) != 3 {
		log.Fatal("usage: server cert.pem key.pem")
	}
	certificate, err := tls.LoadX509KeyPair(os.Args[1], os.Args[2])
	if err != nil {
		log.Fatal(err)
	}
	handler := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fmt.Fprint(w, r.TLS.CurveID)
	})

	for _, groups := range [][]tls.CurveID{
		{tls.X25519MLKEM768, tls.X25519},
		{tls.X25519},
	} {
		config := &tls.Config{
			Certificates:     []tls.Certificate{certificate},
			MinVersion:       tls.VersionTLS13,
			CurvePreferences: groups,
		}
		h2 := httptest.NewUnstartedServer(handler)
		h2.TLS = config
		h2.EnableHTTP2 = true
		h2.StartTLS()

		socket, err := net.ListenPacket("udp4", "127.0.0.1:0")
		if err != nil {
			log.Fatal(err)
		}
		h3 := &http3.Server{TLSConfig: config, Handler: handler}
		go func() { log.Fatal(h3.Serve(socket)) }()

		fmt.Println(h2.Listener.Addr().(*net.TCPAddr).Port, socket.LocalAddr().(*net.UDPAddr).Port)
	}

	select {}
}
