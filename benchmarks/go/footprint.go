package main

import (
	"bufio"
	"fmt"
	"io"
	"os"
)

func run() int {
	input := bufio.NewReader(os.Stdin)
	output := bufio.NewWriter(os.Stdout)
	var seed, rounds uint32
	if _, err := fmt.Fscanln(input, &seed, &rounds); err != nil {
		return 1
	}

	for caseID := uint32(0); caseID < 4; caseID++ {
		fmt.Fprint(output, kernel(caseID, seed, rounds), " ")
	}
	fmt.Fprintln(output)
	if err := output.Flush(); err != nil {
		return 1
	}

	// Keep the process alive after the kernels so the runner can read /proc.
	if _, err := input.ReadByte(); err != io.EOF {
		return 1
	}
	return 0
}

func main() {
	os.Exit(run())
}
