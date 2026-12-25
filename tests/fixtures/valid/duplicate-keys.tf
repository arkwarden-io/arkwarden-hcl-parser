# Terraform accepts a repeated object key and takes the last value.
locals {
  plain = { a = 1, a = 2, "b" = 3, "b" : 4 }
  lines = {
    Name = "x" # one
    /* c */ Name = "y", Name = "z"
    (var.k)    = 1
    (var.k)    = 2
    a == b ? "c" : "d" = 3
    a == b ? "c" : "d" = 4
    -1                 = 5
    -1                 = 6
  }
  nested = merge({ x = { y = 1, y = 2 }, x = [for k in var.l : { z = k, z = k }] }, {
    "${var.p}" = <<-EOT
      { a = 1, a = 2 }
    EOT
    "${var.p}" = { for k, v in var.m : k => v }
  })
}

resource "aws_s3_bucket" "logs" {
  tags = { Env = "a", Env = "b" }
  dynamic "tag" { for_each = { k = 1, k = 2 } }
}

output "one_line" { value = "${{ a = 1, a = 2 }.a}" }
