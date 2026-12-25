// SPDX-License-Identifier: Apache-2.0

// Command shrink states one known limit of this crate for the differential test:
// Terraform reads a number of any size, the parser underneath this crate rejects one
// too large for a 64-bit float, such as 1e309. For each file that holds such a
// number literal, shrink writes a copy in which every one of them is replaced by a
// small number of the same length, so that nothing else moves, and prints the
// position of the file on the command line (from 0) and the path of the copy.
//
//	shrink -out DIR FILE.tf...
package main

import (
	"flag"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/hashicorp/hcl/v2"
	"github.com/hashicorp/hcl/v2/hclsyntax"
)

func main() {
	out := flag.String("out", "", "directory to write the copies to")
	flag.Parse()
	if *out == "" {
		fmt.Fprintln(os.Stderr, "usage: shrink -out DIR FILE.tf...")
		os.Exit(2)
	}
	for i, path := range flag.Args() {
		src, err := os.ReadFile(path)
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(2)
		}
		tokens, _ := hclsyntax.LexConfig(src, path, hcl.InitialPos)
		found := false
		for _, t := range tokens {
			if t.Type != hclsyntax.TokenNumberLit {
				continue
			}
			// ParseFloat answers infinity for exactly the literals that overflow.
			if f, _ := strconv.ParseFloat(string(t.Bytes), 64); math.IsInf(f, 0) {
				// The shortest such literal, 1e309, is longer than "0.".
				copy(src[t.Range.Start.Byte:t.Range.End.Byte], "0."+strings.Repeat("0", len(t.Bytes)-2))
				found = true
			}
		}
		if !found {
			continue
		}
		name := filepath.Join(*out, fmt.Sprintf("s%05d.tf", i))
		if err := os.WriteFile(name, src, 0o644); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(2)
		}
		fmt.Printf("%d\t%s\n", i, name)
	}
}
