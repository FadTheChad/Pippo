package services

type ChatService struct{}

func NewChatService() *ChatService {
	return &ChatService{}
}

// TextPart mirrors the AI SDK's text UIMessage part.
type TextPart struct {
	Type string `json:"type"`
	Text string `json:"text"`
}

// Message mirrors the AI SDK's UIMessage shape.
type Message struct {
	ID    string     `json:"id"`
	Role  string     `json:"role"`
	Parts []TextPart `json:"parts"`
}

// GetMessages returns the mock conversation.
func (c *ChatService) GetMessages() []Message {
	return []Message{
		{
			ID:   "1",
			Role: "user",
			Parts: []TextPart{
				{Type: "text", Text: "Hey! Can you explain what Nuxt UI is in a few words?"},
			},
		},
		{
			ID:   "2",
			Role: "assistant",
			Parts: []TextPart{
				{Type: "text", Text: "**Nuxt UI** is a component library for Vue and Nuxt apps. It gives you:\n\n- 125+ accessible components built on Reka UI\n- Styling powered by Tailwind CSS\n- Dark mode, i18n and theming out of the box\n\nYou drop components like `UButton` or `UChatMessages` into your templates and you are good to go."},
			},
		},
		{
			ID:   "3",
			Role: "user",
			Parts: []TextPart{
				{Type: "text", Text: "Nice. How would a simple button look?"},
			},
		},
		{
			ID:   "4",
			Role: "assistant",
			Parts: []TextPart{
				{Type: "text", Text: "Here you go:\n\n```vue\n<template>\n  <UButton icon=\"i-lucide-rocket\" size=\"lg\">\n    Launch\n  </UButton>\n</template>\n```\n\nThat renders a solid primary button with a rocket icon — no extra CSS needed."},
			},
		},
		{
			ID:   "5",
			Role: "user",
			Parts: []TextPart{
				{Type: "text", Text: "Love it, thanks!"},
			},
		},
		{
			ID:   "6",
			Role: "assistant",
			Parts: []TextPart{
				{Type: "text", Text: "Anytime! This conversation is just hardcoded mock data — wire it up to a backend later to get real answers."},
			},
		},
	}
}

func (c *ChatService) GetAll() []string {
	return []string{"This one is from wails!"}
}
