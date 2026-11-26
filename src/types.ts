export type Conversation = {
  id: string
  databaseId?: number
  title: string
  agent: string
  updated: string
}

// Fields consumed from codeg_lib::models::DbConversationSummary.
export type DbConversationSummary = {
  id: number
  title: string | null
  agent_type: string
  updated_at: string
  status: string
  message_count: number
}
