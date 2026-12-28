module {
  func.func @token_entry_block_arg_requires_parent_producer_trait_without_uses() {
    "test.token.region_without_trait"() ({
    ^bb0(%arg0: token):
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

