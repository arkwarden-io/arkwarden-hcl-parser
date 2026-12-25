# A for expression on its own lines, in a file where an object repeats a key.
records = {
  for o in x : o => {
    record = o
    record = o
  }
}
